# `Program.cs`, with the release of `poc/anonymizer/tests/compare.cs`.
FROM mcr.microsoft.com/dotnet/sdk:10.0 AS build
ADD --checksum=sha256:ee30fb393246f2257f5244d0c510d5b0cfc7004c14505bf4df59cefbb21ea76a https://github.com/microsoft/Tools-for-Health-Data-Anonymization/releases/download/v4.2.2/Microsoft.Health.Fhir.Anonymizer.R4.CommandLineTool.zip /release.zip
RUN apt-get update && apt-get install -y unzip && unzip -q /release.zip -d /release
COPY Program.cs microsoft.csproj /source/
RUN dotnet publish /source -o /app

FROM mcr.microsoft.com/dotnet/aspnet:10.0
COPY --from=build /app /app
USER app
ENV DOTNET_EnableDiagnostics=0
ENTRYPOINT ["dotnet", "/app/microsoft.dll"]
